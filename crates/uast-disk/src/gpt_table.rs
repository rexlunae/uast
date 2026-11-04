//! The GUID partition table, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, GptNode, NodeId, NodeType, Span, TreeBuilder, Uast};

use crate::disk_crc32::crc32;
use crate::disk_source::Source;
use crate::{DiskError, GptPartition, GptPartitionType, Guid};

/// The signature at the start of a GUID table's header.
pub(crate) const SIGNATURE: &[u8; 8] = b"EFI PART";

/// The largest entry array this reader will allocate for: 128 MiB of entries.
const MAX_ENTRY_ARRAY_BYTES: u64 = 128 << 20;

/// A disk's GUID partition table.
///
/// The header at LBA 1 states the disk's geometry and points at an array of
/// entries; each entry names a partition's type, identifier and sector range. The
/// table also states a checksum over itself and one over its entries, so a reader
/// can say not only what the table claims but whether the bytes agree with the
/// claim — which is what [`GptTable::is_intact`] answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GptTable {
    /// The revision, which is `0x0001_0000` for the current table.
    pub revision: u32,
    /// How long the header is, which is 92 bytes for the current one.
    pub header_bytes: u32,
    /// The checksum the header stores for itself.
    pub header_crc: u32,
    /// Whether that checksum matches the header as read.
    pub header_intact: bool,
    /// The disk's own identifier.
    pub disk: Guid,
    /// The sector this header was read from.
    pub current_lba: u64,
    /// The sector the backup header is at.
    pub backup_lba: u64,
    /// The first sector a partition may claim.
    pub first_usable_lba: u64,
    /// The last sector a partition may claim.
    pub last_usable_lba: u64,
    /// The sector the entry array begins at.
    pub entries_lba: u64,
    /// How many entry slots the array holds, used or not.
    pub entry_count: u32,
    /// How long one entry is.
    pub entry_bytes: u32,
    /// The checksum the header stores for the entry array.
    pub entries_crc: u32,
    /// Whether that checksum matches the array as read.
    pub entries_intact: bool,
    /// The partitions, in the order the array holds them, unused slots omitted.
    pub partitions: Vec<GptPartition>,
}

impl GptTable {
    /// Reads the table of a disk whose sectors are `sector_size` bytes.
    ///
    /// The stream must stand at the header, which is the disk's second sector.
    pub fn read<R: Read + Seek>(reader: R, sector_size: u64) -> Result<Self, DiskError> {
        if sector_size == 0 {
            return Err(DiskError::Unknown {
                what: "sector size",
                value: 0,
            });
        }

        let mut source = Source::open(reader)?;
        let header = source.bytes_at(sector_size, 512, "GPT header")?;
        from_header(&mut source, &header, sector_size)
    }

    /// Whether both checksums the table states match the bytes.
    pub fn is_intact(&self) -> bool {
        self.header_intact && self.entries_intact
    }

    /// Why the table is not intact, when it is not.
    pub fn damage(&self) -> Option<&'static str> {
        match (self.header_intact, self.entries_intact) {
            (true, true) => None,
            (false, true) => Some("the header checksum does not match"),
            (true, false) => Some("the entry array checksum does not match"),
            (false, false) => Some("neither checksum matches"),
        }
    }

    /// The partition in `sector`, when one claims it.
    pub fn partition_at(&self, sector: u64) -> Option<&GptPartition> {
        self.partitions
            .iter()
            .find(|partition| partition.first_lba <= sector && sector <= partition.last_lba)
    }

    /// The table as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut partitions = Vec::with_capacity(self.partitions.len());
        for partition in &self.partitions {
            partitions.push(push_partition(&mut builder, partition)?);
        }

        // The header states a claim about itself, and `intact` is the verdict on
        // that claim — two facts, which is why both are here.
        let header = builder.push_leaf(
            GptNode::Header.node_type(),
            Span::EMPTY,
            keyed(&[
                ("revision", integer(u64::from(self.revision))),
                ("header_bytes", integer(u64::from(self.header_bytes))),
                ("header_crc", integer(u64::from(self.header_crc))),
                ("header_intact", AttributeValue::Flag(self.header_intact)),
                ("disk", text(&self.disk.to_string_canonical())),
                ("current_lba", integer(self.current_lba)),
                ("backup_lba", integer(self.backup_lba)),
                ("first_usable_lba", integer(self.first_usable_lba)),
                ("last_usable_lba", integer(self.last_usable_lba)),
                ("entries_lba", integer(self.entries_lba)),
                ("entry_count", integer(u64::from(self.entry_count))),
                ("entry_bytes", integer(u64::from(self.entry_bytes))),
                ("entries_crc", integer(u64::from(self.entries_crc))),
                ("entries_intact", AttributeValue::Flag(self.entries_intact)),
            ]),
        )?;

        let mut children = vec![header];
        children.extend(partitions);
        let disk = builder.push(
            GptNode::Disk.node_type(),
            Span::EMPTY,
            keyed(&[
                ("partitions", integer(self.partitions.len() as u64)),
                ("intact", AttributeValue::Flag(self.is_intact())),
            ]),
            &children,
        )?;
        let root: NodeId = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[disk])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// One partition node.
fn push_partition(
    builder: &mut TreeBuilder,
    partition: &GptPartition,
) -> Result<NodeId, DiskError> {
    let mut attributes = keyed(&[
        ("index", integer(u64::from(partition.index))),
        ("type", text(partition.partition_type.name())),
        (
            "identifier",
            text(&partition.identifier.to_string_canonical()),
        ),
        ("first_lba", integer(partition.first_lba)),
        ("last_lba", integer(partition.last_lba)),
        ("sectors", integer(partition.sectors())),
        ("attributes", integer(partition.attributes)),
    ]);
    // A type the table does not name is identifiable only by its identifier, which
    // is a different fact from the name "other".
    if let Some(guid) = partition.partition_type.guid() {
        attributes.push(("type_guid".to_string(), text(&guid.to_string_canonical())));
    }
    if !partition.name.is_empty() {
        attributes.push(("name".to_string(), text(&partition.name)));
    }

    Ok(builder.push_leaf(GptNode::Partition.node_type(), Span::EMPTY, attributes)?)
}

/// A name as the entries write it: UTF-16, little-endian, zero-padded.
fn utf16_name(bytes: &[u8]) -> String {
    let units: Vec<u16> = (0..bytes.len() / 2)
        .map(|index| u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]))
        .take_while(|unit| *unit != 0)
        .collect();

    String::from_utf16(&units).unwrap_or_default()
}

/// An attribute list as the spine wants it: keys owned, order kept.
fn keyed(pairs: &[(&str, AttributeValue)]) -> Vec<(String, AttributeValue)> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect()
}

fn integer(value: u64) -> AttributeValue {
    AttributeValue::Integer(i64::try_from(value).unwrap_or(i64::MAX))
}

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

fn from_header<R: Read + Seek>(
    source: &mut Source<R>,
    header: &[u8],
    sector_size: u64,
) -> Result<GptTable, DiskError> {
    if &header[..8] != SIGNATURE {
        return Err(DiskError::BadMagic {
            expected: "EFI PART",
            found: [header[0], header[1], header[2], header[3]],
        });
    }

    let u32_at = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
    let u64_at = |offset: usize| u64::from_le_bytes(header[offset..offset + 8].try_into().unwrap());
    let guid_at =
        |offset: usize| Guid::from_le_bytes(header[offset..offset + 16].try_into().unwrap());

    let revision = u32_at(8);
    let header_bytes = u32_at(12);
    let header_crc = u32_at(16);
    if header_bytes < 92 || u64::from(header_bytes) > header.len() as u64 {
        return Err(DiskError::Unknown {
            what: "GPT header length",
            value: u64::from(header_bytes),
        });
    }
    let header_bytes = header_bytes as usize;

    // The checksum is computed over the header with its own field set to
    // zero, which is how a table states a claim about itself.
    let mut checked = header[..header_bytes].to_vec();
    checked[16..20].fill(0);
    let header_intact = crc32(&checked) == header_crc;

    let entries_lba = u64_at(72);
    let entry_count = u32_at(80);
    let entry_bytes = u32_at(84);
    let entries_crc = u32_at(88);

    if entry_bytes < 128 {
        return Err(DiskError::Unknown {
            what: "GPT entry length",
            value: u64::from(entry_bytes),
        });
    }
    let array_bytes = u64::from(entry_count)
        .checked_mul(u64::from(entry_bytes))
        .ok_or(DiskError::Truncated)?;
    if array_bytes > MAX_ENTRY_ARRAY_BYTES {
        return Err(DiskError::Oversized {
            what: "GPT entry array",
            declared: array_bytes,
            limit: MAX_ENTRY_ARRAY_BYTES,
        });
    }

    let array_at = entries_lba
        .checked_mul(sector_size)
        .ok_or(DiskError::Truncated)?;
    let array = source.bytes_at(array_at, array_bytes, "GPT entry array")?;
    let entries_intact = crc32(&array) == entries_crc;

    // An unused slot names no type, and a slot is not a partition: the table
    // keeps 128 of them whatever the disk holds.
    let mut partitions = Vec::new();
    for index in 0..entry_count {
        let start = (index as usize) * (entry_bytes as usize);
        let entry = &array[start..start + (entry_bytes as usize)];
        let partition_type =
            GptPartitionType::from_guid(Guid::from_le_bytes(entry[0..16].try_into().unwrap()));
        if partition_type == GptPartitionType::Unused {
            continue;
        }

        partitions.push(GptPartition {
            index,
            partition_type,
            identifier: Guid::from_le_bytes(entry[16..32].try_into().unwrap()),
            first_lba: u64::from_le_bytes(entry[32..40].try_into().unwrap()),
            last_lba: u64::from_le_bytes(entry[40..48].try_into().unwrap()),
            attributes: u64::from_le_bytes(entry[48..56].try_into().unwrap()),
            name: utf16_name(&entry[56..128]),
        });
    }

    Ok(GptTable {
        revision,
        header_bytes: header_bytes as u32,
        header_crc,
        header_intact,
        disk: guid_at(56),
        current_lba: u64_at(24),
        backup_lba: u64_at(32),
        first_usable_lba: u64_at(40),
        last_usable_lba: u64_at(48),
        entries_lba,
        entry_count,
        entry_bytes,
        entries_crc,
        entries_intact,
        partitions,
    })
}

#[cfg(test)]
mod tests {
    use super::GptTable;
    use crate::{DiskError, GptPartitionType};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, GptNode, LanguageBearing, Uast};

    /// A disk of four sectors: a blank first sector, a header, an entry array with
    /// one EFI system partition, and a blank last sector.
    fn disk() -> Vec<u8> {
        const SECTOR: usize = 512;
        let mut bytes = vec![0u8; SECTOR * 4];

        // The header, at LBA 1.
        let header = &mut bytes[SECTOR..SECTOR * 2];
        header[..8].copy_from_slice(b"EFI PART");
        header[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        header[12..16].copy_from_slice(&92u32.to_le_bytes());
        header[24..32].copy_from_slice(&1u64.to_le_bytes()); // current LBA
        header[32..40].copy_from_slice(&3u64.to_le_bytes()); // backup LBA
        header[40..48].copy_from_slice(&2u64.to_le_bytes()); // first usable
        header[48..56].copy_from_slice(&2u64.to_le_bytes()); // last usable
        header[72..80].copy_from_slice(&2u64.to_le_bytes()); // entries at LBA 2
        header[80..84].copy_from_slice(&2u32.to_le_bytes()); // two slots
        header[84..88].copy_from_slice(&128u32.to_le_bytes()); // 128-byte entries

        // The entries, at LBA 2: an EFI system partition, then an unused slot.
        let entries = &mut bytes[SECTOR * 2..SECTOR * 2 + 256];
        let efi = GptPartitionType::EfiSystem
            .guid()
            .expect("a GUID")
            .to_le_bytes();
        entries[..16].copy_from_slice(&efi);
        entries[16..32].copy_from_slice(&[0x11; 16]);
        entries[32..40].copy_from_slice(&2u64.to_le_bytes());
        entries[40..48].copy_from_slice(&2u64.to_le_bytes());
        for (index, unit) in "EFI".encode_utf16().enumerate() {
            entries[56 + index * 2..58 + index * 2].copy_from_slice(&unit.to_le_bytes());
        }

        // The array's checksum goes in the header, then the header's own checksum
        // over itself with that field zeroed.
        let array_crc = crate::disk_crc32::crc32(&bytes[SECTOR * 2..SECTOR * 2 + 256]);
        bytes[SECTOR + 88..SECTOR + 92].copy_from_slice(&array_crc.to_le_bytes());
        let mut checked = bytes[SECTOR..SECTOR + 92].to_vec();
        checked[16..20].fill(0);
        let header_crc = crate::disk_crc32::crc32(&checked);
        bytes[SECTOR + 16..SECTOR + 20].copy_from_slice(&header_crc.to_le_bytes());

        bytes
    }

    #[test]
    fn a_table_is_read_with_its_checksums_verified() {
        let bytes = disk();
        let table = GptTable::read(Cursor::new(&bytes), 512).expect("a table");

        assert_eq!(table.revision, 0x0001_0000);
        assert_eq!(table.header_bytes, 92);
        assert!(table.header_intact, "{:?}", table.damage());
        assert!(table.entries_intact);
        assert!(table.is_intact());
        assert_eq!(table.damage(), None);
        assert_eq!(table.entry_count, 2);
        assert_eq!(table.entries_lba, 2);
        assert_eq!(table.first_usable_lba, 2);

        // The unused slot is not a partition.
        assert_eq!(table.partitions.len(), 1);
        let efi = &table.partitions[0];
        assert_eq!(efi.index, 0);
        assert_eq!(efi.partition_type, GptPartitionType::EfiSystem);
        assert_eq!(efi.name, "EFI");
        assert_eq!(efi.first_lba, 2);
        assert_eq!(efi.sectors(), 1);
        assert_eq!(table.partition_at(2).map(|p| p.index), Some(0));
        assert_eq!(table.partition_at(3), None);
    }

    #[test]
    fn a_changed_byte_is_reported_rather_than_believed() {
        // Flip a byte of the entry array: the header still claims one checksum and
        // the bytes now hold another.
        let mut bytes = disk();
        bytes[512 * 2 + 8] ^= 0xFF;
        let table = GptTable::read(Cursor::new(&bytes), 512).expect("a table");

        assert!(table.header_intact);
        assert!(!table.entries_intact);
        assert!(!table.is_intact());
        assert_eq!(
            table.damage(),
            Some("the entry array checksum does not match")
        );
    }

    #[test]
    fn a_sector_that_is_not_a_header_is_refused() {
        let bytes = vec![0u8; 1024];

        assert_eq!(
            GptTable::read(Cursor::new(&bytes), 512),
            Err(DiskError::BadMagic {
                expected: "EFI PART",
                found: [0, 0, 0, 0]
            })
        );
    }

    #[test]
    fn the_table_becomes_a_tree_that_carries_its_verdict() {
        let bytes = disk();
        let table = GptTable::read(Cursor::new(&bytes), 512).expect("a table");
        let Uast::Tree(tree) = table.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::GPT));
        let disk_node = tree.body().expect("a root has one body");
        assert_eq!(tree.node(disk_node).node_type, GptNode::Disk.node_type());
        assert_eq!(
            tree.node(disk_node).attribute("partitions"),
            Some(&AttributeValue::Integer(1))
        );
        assert_eq!(
            tree.node(disk_node).attribute("intact"),
            Some(&AttributeValue::Flag(true))
        );

        let partition = tree.node(disk_node).children[1];
        assert_eq!(
            tree.node(partition).node_type,
            GptNode::Partition.node_type()
        );
        assert_eq!(
            tree.node(partition).attribute("type"),
            Some(&AttributeValue::Text("efi-system".to_string()))
        );
        // The identifier is recorded beside the name, because the name is the
        // table's word for it and the identifier is the table's authority.
        assert!(tree.node(partition).attribute("type_guid").is_some());
    }

    /// The GUID tables of the disk images on this machine.
    #[test]
    #[ignore = "reads the disk images on this machine"]
    fn a_real_disk_table_is_read() {
        let paths = [
            "/home/tserica/ferric-cet/harddrive.img",
            "/home/tserica/nvme-perf-work/baseline-ci.img",
        ];

        let mut checked = 0;
        for path in paths {
            let Ok(handle) = std::fs::File::open(path) else {
                continue;
            };
            let table = GptTable::read(handle, 512).expect("a table");

            // Both checksums a real table states verify.
            assert!(table.is_intact(), "{path}: {:?}", table.damage());
            assert_eq!(table.revision, 0x0001_0000);
            assert_eq!(table.entry_count, 128);
            assert_eq!(table.entry_bytes, 128);

            // Each holds the same three partitions: a BIOS boot slot, an EFI
            // system partition and one Linux filesystem spanning the rest.
            assert_eq!(table.partitions.len(), 3, "{path}");
            assert_eq!(
                table.partitions[0].partition_type,
                GptPartitionType::BiosBoot
            );
            assert_eq!(
                table.partitions[1].partition_type,
                GptPartitionType::EfiSystem
            );
            assert_eq!(
                table.partitions[2].partition_type,
                GptPartitionType::LinuxFilesystem
            );
            assert_eq!(table.partitions[1].name, "EFI");
            assert_eq!(table.partitions[2].first_lba, 4096);
            checked += 1;
        }

        assert!(checked > 0, "no disk image was readable");
    }
}
