//! The master boot record, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, MbrNode, NodeId, NodeType, Span, TreeBuilder, Uast};

use crate::disk_source::Source;
use crate::{DiskError, MbrPartition};

/// The two bytes a boot record ends with.
pub(crate) const SIGNATURE: [u8; 2] = [0x55, 0xAA];

/// The first sector of a disk.
///
/// The record holds executable code, a disk identifier and four partition
/// records, and a modern disk uses one record as a placeholder covering the GUID
/// table that follows. [`MbrRecord::carries_gpt`] is what that placeholder means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MbrRecord {
    /// The identifier at byte 440, which a bootloader and Windows both read.
    pub disk_id: u32,
    /// The partitions, in record order, unused records omitted.
    pub partitions: Vec<MbrPartition>,
}

impl MbrRecord {
    /// Reads the record from the start of a disk.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let sector = source.bytes_at(0, 512, "master boot record")?;
        Self::from_sector(&sector)
    }

    /// Reads the record from its sector.
    pub fn from_sector(sector: &[u8]) -> Result<Self, DiskError> {
        if sector.len() < 512 {
            return Err(DiskError::Truncated);
        }
        if sector[510..512] != SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "0x55AA",
                found: [sector[508], sector[509], sector[510], sector[511]],
            });
        }

        let mut partitions = Vec::new();
        for index in 0..4u8 {
            let start = 446 + usize::from(index) * 16;
            let record = &sector[start..start + 16];
            let partition_type = crate::MbrPartitionType::from_code(record[4]);
            // An empty record names no type, and an empty record is not a record.
            if partition_type == crate::MbrPartitionType::Empty {
                continue;
            }

            partitions.push(MbrPartition {
                index,
                bootable: record[0] == 0x80,
                partition_type,
                first_lba: u32::from_le_bytes(record[8..12].try_into().unwrap()),
                sectors: u32::from_le_bytes(record[12..16].try_into().unwrap()),
            });
        }

        Ok(Self {
            disk_id: u32::from_le_bytes(sector[440..444].try_into().unwrap()),
            partitions,
        })
    }

    /// Whether a record says the rest of the disk is a GUID table.
    pub fn carries_gpt(&self) -> bool {
        self.partitions
            .iter()
            .any(|partition| partition.partition_type.is_protective())
    }

    /// The record as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut partitions = Vec::with_capacity(self.partitions.len());
        for partition in &self.partitions {
            partitions.push(push_partition(&mut builder, partition)?);
        }

        let record = builder.push_leaf(
            MbrNode::Record.node_type(),
            Span::EMPTY,
            vec![
                (
                    "disk_id".to_string(),
                    AttributeValue::Text(format!("{:08X}", self.disk_id)),
                ),
                (
                    "partitions".to_string(),
                    AttributeValue::Integer(self.partitions.len() as i64),
                ),
                (
                    "carries_gpt".to_string(),
                    AttributeValue::Flag(self.carries_gpt()),
                ),
            ],
        )?;

        let mut children = vec![record];
        children.extend(partitions);
        let disk = builder.push(
            MbrNode::Disk.node_type(),
            Span::EMPTY,
            Vec::new(),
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
    partition: &MbrPartition,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "index".to_string(),
            AttributeValue::Integer(i64::from(partition.index)),
        ),
        (
            "type".to_string(),
            AttributeValue::Text(partition.partition_type.name().to_string()),
        ),
        (
            "first_lba".to_string(),
            AttributeValue::Integer(i64::from(partition.first_lba)),
        ),
        (
            "sectors".to_string(),
            AttributeValue::Integer(i64::from(partition.sectors)),
        ),
    ];
    if partition.bootable {
        attributes.push(("bootable".to_string(), AttributeValue::Flag(true)));
    }
    // A type the table does not name is identifiable only by its byte.
    if let crate::MbrPartitionType::Other(code) = partition.partition_type {
        attributes.push((
            "type_code".to_string(),
            AttributeValue::Integer(i64::from(code)),
        ));
    }

    Ok(builder.push_leaf(MbrNode::Partition.node_type(), Span::EMPTY, attributes)?)
}

#[cfg(test)]
mod tests {
    use super::MbrRecord;
    use crate::{DiskError, MbrPartitionType};
    use uast_core::{AttributeValue, DialectId, LanguageBearing, MbrNode, Uast};

    /// A boot sector with one protective record, as a GUID disk writes it.
    fn protective() -> Vec<u8> {
        let mut sector = vec![0u8; 512];
        sector[440..444].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        let record = &mut sector[446..462];
        record[0] = 0x80; // bootable
        record[4] = 0xEE; // GPT protective
        record[8..12].copy_from_slice(&1u32.to_le_bytes());
        record[12..16].copy_from_slice(&524_287u32.to_le_bytes());
        sector[510..512].copy_from_slice(&super::SIGNATURE);
        sector
    }

    #[test]
    fn a_record_is_read_into_its_parts() {
        let record = MbrRecord::from_sector(&protective()).expect("a record");

        assert_eq!(record.disk_id, 0x1234_5678);
        assert_eq!(record.partitions.len(), 1);
        let partition = record.partitions[0];
        assert_eq!(partition.index, 0);
        assert!(partition.bootable);
        assert_eq!(partition.partition_type, MbrPartitionType::Protective);
        assert_eq!(partition.first_lba, 1);
        assert_eq!(partition.sectors, 524_287);
        assert!(record.carries_gpt());
    }

    #[test]
    fn an_empty_sector_is_a_record_with_no_partitions() {
        let mut sector = vec![0u8; 512];
        sector[510..512].copy_from_slice(&super::SIGNATURE);
        let record = MbrRecord::from_sector(&sector).expect("a record");

        assert!(record.partitions.is_empty());
        assert!(!record.carries_gpt());
    }

    #[test]
    fn a_sector_without_the_signature_is_refused() {
        assert_eq!(
            MbrRecord::from_sector(&[0u8; 512]),
            Err(DiskError::BadMagic {
                expected: "0x55AA",
                found: [0, 0, 0, 0]
            })
        );
        assert_eq!(
            MbrRecord::from_sector(&[0u8; 100]),
            Err(DiskError::Truncated)
        );
    }

    #[test]
    fn the_record_becomes_a_tree_that_says_a_table_follows() {
        let record = MbrRecord::from_sector(&protective()).expect("a record");
        let Uast::Tree(tree) = record.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::MBR));
        let disk = tree.body().expect("a root has one body");
        assert_eq!(tree.node(disk).node_type, MbrNode::Disk.node_type());
        let sector = tree.node(disk).children[0];
        assert_eq!(
            tree.node(sector).attribute("carries_gpt"),
            Some(&AttributeValue::Flag(true))
        );
        let partition = tree.node(disk).children[1];
        assert_eq!(
            tree.node(partition).attribute("type"),
            Some(&AttributeValue::Text("gpt-protective".to_string()))
        );
    }

    /// The boot sectors of the disk images on this machine.
    #[test]
    #[ignore = "reads the disk images on this machine"]
    fn a_real_boot_sector_is_read() {
        let paths = [
            "/home/tserica/ferric-cet/harddrive.img",
            "/home/tserica/nvme-perf-work/baseline-ci.img",
            "/home/tserica/mmurtl-rs/disk-amd64.img",
        ];

        let mut checked = 0;
        for path in paths {
            let Ok(handle) = std::fs::File::open(path) else {
                continue;
            };
            let record = MbrRecord::read(handle).expect("a record");
            checked += 1;

            if path.contains("harddrive") || path.contains("baseline") {
                // A GUID disk: one protective record covering the whole disk.
                assert!(record.carries_gpt(), "{path}");
                assert_eq!(record.partitions.len(), 1);
                assert_eq!(record.partitions[0].first_lba, 1);
                assert_eq!(record.partitions[0].sectors, 524_287);
            } else {
                // A boot-only image: the signature, and no records at all.
                assert!(record.partitions.is_empty(), "{path}");
            }
        }

        assert!(checked > 0, "no disk image was readable");
    }
}
