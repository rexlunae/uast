//! A qcow2 image, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Qcow2Node, Span, TreeBuilder, Uast};

use crate::disk_source::Source;
use crate::qcow2_header::header_of;
use crate::{DiskError, Qcow2Cluster, Qcow2ClusterState, Qcow2Header, Qcow2Region};

/// An entry's flag: the cluster reads as zeros.
const ENTRY_ZERO: u64 = 1;
/// An entry's flag: the cluster is a compressed stream.
const ENTRY_COMPRESSED: u64 = 1 << 62;
/// The bits of a standard entry that give the host offset, which is cluster-aligned.
const ENTRY_OFFSET: u64 = 0x00FF_FFFF_FFFF_FE00;
/// The bits of a compressed entry that give the stream's offset.
///
/// Unlike a standard entry this is *not* sector-aligned: one stream begins where the
/// previous one finished, so bits 0-8 belong to the offset rather than being reserved.
const ENTRY_STREAM_OFFSET: u64 = 0x00FF_FFFF_FFFF_FFFF;

/// The most level-1 entries this reader will walk.
const MAX_REGIONS: u64 = 1 << 20;

/// How many eight-byte entries one level-2 table holds.
///
/// A level-2 table is *one cluster*, so the count follows the cluster size: 8192
/// entries at the usual 64 KiB, and a different number for every other size. Fixing
/// it at 512 — which is what the first draft did — puts the clusters of an image
/// whose cluster size is not 64 KiB in the wrong region.
fn entries_per_table(cluster_bytes: u64) -> u64 {
    cluster_bytes / 8
}

/// A qcow2 image: a virtual disk mapped onto a file by a two-level table.
///
/// The level-1 table names level-2 tables, and each of those answers for as many
/// clusters as one table holds — one cluster's worth of eight-byte entries, so 8192 at
/// the usual 64 KiB and a different count for every other cluster size.
/// [`Qcow2Image::read`] walks both levels and reports, per cluster, whether its bytes
/// are in this file, compressed in this file, zeros, or in the image this one was built
/// from — which is the question the format exists to answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qcow2Image {
    /// What the image says about itself.
    pub header: Qcow2Header,
    /// The regions, in virtual order.
    pub regions: Vec<Qcow2Region>,
}

impl Qcow2Image {
    /// Reads an image's header and both levels of its mapping.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let header = header_of(&mut source)?;
        // Two incompatible features change what an entry table *means*: an external
        // data file keeps the payloads in another file, and extended L2 entries use a
        // wider entry. Following the ordinary layout anyway would report offsets that
        // are wrong rather than missing, so the layout is refused instead.
        for (set, what) in [
            (header.uses_external_data(), "an external data file"),
            (header.uses_extended_l2(), "extended L2 entries"),
        ] {
            if set {
                return Err(DiskError::Unsupported { what });
            }
        }
        let regions = read_regions(&mut source, &header)?;

        Ok(Self { header, regions })
    }

    /// How many clusters of the virtual disk are held in this file.
    pub fn present(&self) -> usize {
        self.regions.iter().map(Qcow2Region::present).sum()
    }

    /// The state of one cluster of the virtual disk, when the image covers it.
    ///
    /// A cluster the tables do not mention is unwritten: it reads as zeros, or as
    /// the backing file's bytes when the image has one.
    pub fn cluster_at(&self, cluster: u64) -> Option<Qcow2Cluster> {
        let per_table = entries_per_table(self.header.cluster_bytes());
        let index = cluster / per_table;
        let virtual_bytes = self.header.virtual_bytes;
        if cluster
            .checked_mul(self.header.cluster_bytes())
            .is_none_or(|byte| byte >= virtual_bytes)
        {
            return None;
        }

        let region = self
            .regions
            .iter()
            .find(|region| u64::from(region.index) == index)?;

        if let Some(cluster) = region
            .clusters
            .iter()
            .find(|candidate| candidate.virtual_cluster == cluster)
        {
            return Some(*cluster);
        }
        if region.unwritten == 0 {
            return None;
        }

        Some(Qcow2Cluster {
            virtual_cluster: cluster,
            state: if self.header.has_backing_file() {
                Qcow2ClusterState::Backing { level: 1 }
            } else {
                Qcow2ClusterState::Zero
            },
        })
    }

    /// The bytes of the virtual disk a cluster answers for, when they are stored in
    /// this file uncompressed.
    ///
    /// A compressed cluster's bytes in the file are a stream, not the cluster's
    /// contents: this returns `None` for one, because decoding needs the algorithm
    /// and a method that returned the encoded bytes under this name would be lying
    /// about what it read. Use [`Qcow2Cluster::state`] for the stream's range.
    pub fn read_cluster<R: Read + Seek>(
        &self,
        reader: R,
        cluster: u64,
    ) -> Result<Option<Vec<u8>>, DiskError> {
        let Some(cluster) = self.cluster_at(cluster) else {
            return Ok(None);
        };
        let Some((begin, end)) = cluster.state.range() else {
            return Ok(None);
        };
        if matches!(cluster.state, Qcow2ClusterState::Compressed { .. }) {
            return Ok(None);
        }

        // A cluster is payload, not a structure: its length is the geometry the
        // header already validated, so it is read into a buffer of exactly that size
        // rather than through the smaller bound a metadata table is held to.
        let length = usize::try_from(end - begin).map_err(|_| DiskError::Truncated)?;
        let mut bytes = vec![0u8; length];
        let mut source = Source::open(reader)?;
        source.read_at(begin, &mut bytes)?;

        Ok(Some(bytes))
    }

    /// The image as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = vec![push_header(&mut builder, &self.header)?];
        for region in &self.regions {
            children.push(push_region(&mut builder, region, &self.header)?);
        }

        let image = builder.push(
            Qcow2Node::Image.node_type(),
            Span::EMPTY,
            vec![
                (
                    "regions".to_string(),
                    AttributeValue::Integer(self.regions.len() as i64),
                ),
                (
                    "present".to_string(),
                    AttributeValue::Integer(self.present() as i64),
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

/// Both levels of the mapping.
fn read_regions<R: Read + Seek>(
    source: &mut Source<R>,
    header: &Qcow2Header,
) -> Result<Vec<Qcow2Region>, DiskError> {
    let mut regions = Vec::new();
    let entries = u64::from(header.l1_entries);
    if entries > MAX_REGIONS {
        return Err(DiskError::Oversized {
            what: "level-1 table",
            declared: entries,
            limit: MAX_REGIONS,
        });
    }

    for index in 0..header.l1_entries {
        let entry = source.u64_be_at(header.l1_offset + u64::from(index) * 8)?;
        let table_offset = entry & ENTRY_OFFSET;
        // A level-1 entry answers for one table's worth of clusters, but only those
        // inside the virtual disk are clusters of this image at all.
        let per_table = entries_per_table(header.cluster_bytes());
        let remaining = header
            .clusters()
            .saturating_sub(u64::from(index) * per_table);
        if table_offset == 0 {
            // An empty level-1 entry answers for unwritten clusters: not in this
            // file, and not written anywhere else either.
            regions.push(Qcow2Region {
                index,
                table_offset: None,
                unwritten: u32::try_from(per_table.min(remaining)).unwrap_or(u32::MAX),
                clusters: Vec::new(),
            });
            continue;
        }

        // A table is one cluster, and at the largest cluster size that is more
        // entries than a structure read may allocate — but only the entries the
        // virtual disk actually reaches are read, so the buffer is bounded by the
        // disk's own size as well.
        let needed = per_table.min(remaining).max(1);
        let length = usize::try_from(needed * 8).map_err(|_| DiskError::Truncated)?;
        let mut table = vec![0u8; length];
        source.read_at(table_offset, &mut table)?;

        let mut clusters = Vec::new();
        let mut unwritten = 0u32;
        for position in 0..per_table {
            let start = position as usize * 8;
            // Beyond the virtual disk the table holds nothing to report.
            if start + 8 > table.len() {
                break;
            }
            let entry = u64::from_be_bytes(table[start..start + 8].try_into().unwrap());
            if entry == 0 {
                unwritten += 1;
                continue;
            }

            let virtual_cluster = u64::from(index) * per_table + position;
            // The compressed flag is tested first: bits 0-8 of a compressed entry are
            // its sector count, so bit 0 being set does not mean "reads as zeros".
            let state = if entry & ENTRY_COMPRESSED != 0 {
                compressed_state(entry)
            } else if entry & ENTRY_ZERO != 0 {
                Qcow2ClusterState::Zero
            } else {
                let begin = entry & ENTRY_OFFSET;
                Qcow2ClusterState::Host {
                    begin,
                    end: begin + header.cluster_bytes(),
                }
            };

            clusters.push(Qcow2Cluster {
                virtual_cluster,
                state,
            });
        }

        regions.push(Qcow2Region {
            index,
            table_offset: Some(table_offset),
            unwritten,
            clusters,
        });
    }

    Ok(regions)
}

/// Where a compressed cluster's stream is.
///
/// Bits 0–55 of the entry are the stream's byte offset, and bit 62 says the entry is
/// compressed. Nothing in the table gives the stream's *length*: it ends where the
/// decompressor stops, which is why a compressed cluster's length in the file is not
/// its length on the disk and why only the offset is recorded. The offset is not
/// sector-aligned — consecutive streams follow one another immediately, and reading
/// eight bytes at a sector boundary as a size would read the compressed payload.
fn compressed_state(entry: u64) -> Qcow2ClusterState {
    Qcow2ClusterState::Compressed {
        begin: entry & ENTRY_STREAM_OFFSET,
    }
}

fn push_header(builder: &mut TreeBuilder, header: &Qcow2Header) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(header.version)),
        ),
        (
            "cluster_bits".to_string(),
            AttributeValue::Integer(i64::from(header.cluster_bits)),
        ),
        (
            "cluster_bytes".to_string(),
            AttributeValue::Integer(integer(header.cluster_bytes())),
        ),
        (
            "virtual_bytes".to_string(),
            AttributeValue::Integer(integer(header.virtual_bytes)),
        ),
        (
            "clusters".to_string(),
            AttributeValue::Integer(integer(header.clusters())),
        ),
        (
            "l1_entries".to_string(),
            AttributeValue::Integer(i64::from(header.l1_entries)),
        ),
        (
            "l1_offset".to_string(),
            AttributeValue::Integer(integer(header.l1_offset)),
        ),
        (
            "refcount_offset".to_string(),
            AttributeValue::Integer(integer(header.refcount_offset)),
        ),
        (
            "snapshots".to_string(),
            AttributeValue::Integer(i64::from(header.snapshots)),
        ),
        (
            "compression".to_string(),
            AttributeValue::Text(header.compression.name().to_string()),
        ),
    ];

    // The chain is the fact the format added the field for: a name naming an image
    // is a different fact from no name at all.
    if let Some(backing) = &header.backing_file {
        attributes.push((
            "backing_file".to_string(),
            AttributeValue::Text(backing.clone()),
        ));
    }

    Ok(builder.push_leaf(Qcow2Node::Header.node_type(), Span::EMPTY, attributes)?)
}

fn push_region(
    builder: &mut TreeBuilder,
    region: &Qcow2Region,
    header: &Qcow2Header,
) -> Result<NodeId, DiskError> {
    let mut children = Vec::with_capacity(region.clusters.len());
    for cluster in &region.clusters {
        children.push(push_cluster(builder, cluster, header)?);
    }

    Ok(builder.push(
        Qcow2Node::Region.node_type(),
        Span::EMPTY,
        vec![
            (
                "index".to_string(),
                AttributeValue::Integer(i64::from(region.index)),
            ),
            (
                "table_offset".to_string(),
                AttributeValue::Integer(integer(region.table_offset.unwrap_or(0))),
            ),
            (
                "clusters".to_string(),
                AttributeValue::Integer(i64::from(region.clusters_total())),
            ),
            (
                "unwritten".to_string(),
                AttributeValue::Integer(i64::from(region.unwritten)),
            ),
        ],
        &children,
    )?)
}

fn push_cluster(
    builder: &mut TreeBuilder,
    cluster: &Qcow2Cluster,
    header: &Qcow2Header,
) -> Result<NodeId, DiskError> {
    let mut attributes = vec![
        (
            "virtual_cluster".to_string(),
            AttributeValue::Integer(integer(cluster.virtual_cluster)),
        ),
        (
            "virtual_byte".to_string(),
            AttributeValue::Integer(integer(cluster.virtual_byte(header.cluster_bytes()))),
        ),
        (
            "state".to_string(),
            AttributeValue::Text(cluster.state.name().to_string()),
        ),
    ];
    // The range is the fact: a cluster held in this file names its bytes, and one
    // that is not says so by having no range rather than an empty one.
    if let Some((begin, end)) = cluster.state.range() {
        attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
        attributes.push(("end".to_string(), AttributeValue::Integer(integer(end))));
    }
    // A compressed cluster names where its stream starts and no end: the length is a
    // property of the stream, not of the table.
    if let Some(begin) = cluster.state.stream_offset() {
        attributes.push((
            "stream_offset".to_string(),
            AttributeValue::Integer(integer(begin)),
        ));
    }
    if let Qcow2ClusterState::Backing { level } = cluster.state {
        attributes.push((
            "level".to_string(),
            AttributeValue::Integer(i64::from(level)),
        ));
    }

    Ok(builder.push_leaf(Qcow2Node::Cluster.node_type(), Span::EMPTY, attributes)?)
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::Qcow2Image;
    use crate::{DiskError, Qcow2ClusterState};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, LanguageBearing, Qcow2Node, Uast};

    const CLUSTER_BYTES: usize = 65_536;

    /// A cluster-aligned image: header, level-1 table, level-2 table, one written
    /// cluster, and a virtual disk of three clusters.
    fn image() -> Vec<u8> {
        const L1: usize = 0x3_0000;
        const L2: usize = 0x4_0000;
        const DATA: usize = 0x5_0000;

        let mut bytes = vec![0u8; DATA + CLUSTER_BYTES];
        // The magic, version and cluster size, all of them big-endian.
        bytes[0..4].copy_from_slice(&0x5146_49FBu32.to_be_bytes());
        bytes[4..8].copy_from_slice(&3u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&16u32.to_be_bytes()); // 64 KiB clusters
        bytes[24..32].copy_from_slice(&((CLUSTER_BYTES * 3) as u64).to_be_bytes());
        bytes[36..40].copy_from_slice(&1u32.to_be_bytes()); // one level-1 entry
        bytes[40..48].copy_from_slice(&(L1 as u64).to_be_bytes());
        bytes[96..100].copy_from_slice(&4u32.to_be_bytes()); // refcount order
        bytes[100..104].copy_from_slice(&112u32.to_be_bytes()); // header length

        // The level-1 entry names the level-2 table.
        bytes[L1..L1 + 8].copy_from_slice(&(L2 as u64).to_be_bytes());
        // Cluster 0 is written here, cluster 1 reads as zeros, cluster 2 is absent.
        bytes[L2..L2 + 8].copy_from_slice(&(DATA as u64).to_be_bytes());
        bytes[L2 + 8..L2 + 16].copy_from_slice(&1u64.to_be_bytes());

        // The written cluster holds a pattern, so a read can recognise it.
        let fill: Vec<u8> = (0..CLUSTER_BYTES)
            .map(|index| (index % 251) as u8)
            .collect();
        bytes[DATA..DATA + CLUSTER_BYTES].copy_from_slice(&fill);

        bytes
    }

    #[test]
    fn an_image_is_read_into_its_mapping() {
        let bytes = image();
        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");

        // Every field of the header is big-endian, which is what makes the version
        // read as 3 instead of 0x03000000.
        assert_eq!(image.header.version, 3);
        assert_eq!(image.header.cluster_bits, 16);
        assert_eq!(image.header.cluster_bytes(), CLUSTER_BYTES as u64);
        assert_eq!(image.header.virtual_bytes, (CLUSTER_BYTES * 3) as u64);
        assert_eq!(image.header.clusters(), 3);
        assert_eq!(image.header.l1_entries, 1);
        assert_eq!(image.header.snapshots, 0);
        assert!(!image.header.has_backing_file());
        assert_eq!(image.header.compression.name(), "zlib");

        assert_eq!(image.regions.len(), 1);
        let region = &image.regions[0];
        assert_eq!(region.index, 0);
        assert_eq!(region.table_offset, Some(0x4_0000));
        assert_eq!(region.clusters_total(), 3);
        assert_eq!(region.unwritten, 1);
        assert_eq!(image.present(), 1);
    }

    #[test]
    fn a_cluster_says_where_its_bytes_are() {
        let bytes = image();
        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");

        // Written: the bytes are the cluster that follows the table.
        assert_eq!(
            image.cluster_at(0).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Host {
                begin: 0x5_0000,
                end: 0x6_0000
            })
        );
        // Explicitly zero: allocated and holding nothing.
        assert_eq!(
            image.cluster_at(1).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Zero)
        );
        // Unwritten: no backing file, so it reads as zeros too.
        assert_eq!(
            image.cluster_at(2).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Zero)
        );
        // Past the end of the virtual disk there is no cluster at all.
        assert!(image.cluster_at(3).is_none());
    }

    #[test]
    fn the_bytes_of_a_written_cluster_can_be_read_back() {
        let bytes = image();
        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");

        let cluster = image
            .read_cluster(Cursor::new(&bytes), 0)
            .expect("a read")
            .expect("a cluster in this file");
        assert_eq!(cluster.len(), CLUSTER_BYTES);
        assert_eq!(cluster[0], 0);
        assert_eq!(cluster[100], 100);
        assert_eq!(cluster[251], 0, "the pattern wraps at 251");

        // A cluster that lives nowhere in this file has no bytes to read.
        assert_eq!(image.read_cluster(Cursor::new(&bytes), 1), Ok(None));
    }

    /// An image whose only content is its header, a level-1 table of `entries`
    /// empty slots, and `clusters` clusters of virtual disk of `bits` cluster size.
    fn empty_image(bits: u32, clusters: u64, entries: u32) -> Vec<u8> {
        const L1: usize = 0x1_0000;

        let mut bytes = vec![0u8; L1 + entries as usize * 8];
        bytes[0..4].copy_from_slice(&0x5146_49FBu32.to_be_bytes());
        bytes[4..8].copy_from_slice(&3u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&bits.to_be_bytes());
        bytes[24..32].copy_from_slice(&(clusters << bits).to_be_bytes());
        bytes[36..40].copy_from_slice(&entries.to_be_bytes());
        bytes[40..48].copy_from_slice(&(L1 as u64).to_be_bytes());
        bytes[96..100].copy_from_slice(&4u32.to_be_bytes());
        bytes[100..104].copy_from_slice(&112u32.to_be_bytes());

        bytes
    }

    #[test]
    fn a_table_answers_for_the_clusters_its_cluster_size_allows() {
        // A level-2 table is one cluster, so with 128 KiB clusters it answers for
        // 16384 clusters, not 512: cluster 9000 belongs to level-1 entry 0.
        let bytes = empty_image(17, 17_000, 2);
        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.header.cluster_bytes(), 131_072);
        assert_eq!(image.regions[0].clusters_total(), 16_384);
        assert_eq!(
            image.cluster_at(9_000).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Zero),
            "the second table does not start until cluster 16384"
        );
        // The second table answers for the rest of the disk, and no more.
        assert_eq!(image.regions[1].clusters_total(), 616);
        assert_eq!(
            image.cluster_at(16_999).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Zero)
        );
        assert!(image.cluster_at(17_000).is_none(), "past the virtual disk");
    }

    #[test]
    fn a_compressed_cluster_names_its_stream_in_the_entry() {
        // Bits 0-55 of the entry are the stream's offset, and they are not aligned:
        // consecutive streams follow one another, so the second cluster of a real
        // image begins 81 bytes into the first one.
        let mut bytes = image();
        bytes[0x4_0000..0x4_0008].copy_from_slice(&(1u64 << 62 | 0x5_0051).to_be_bytes());

        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");
        let state = image.cluster_at(0).map(|cluster| cluster.state);
        assert_eq!(
            state,
            Some(Qcow2ClusterState::Compressed { begin: 0x5_0051 })
        );
        assert_eq!(
            state.and_then(|state| state.stream_offset()),
            Some(0x5_0051)
        );
        // The bytes at that offset are a stream, not the cluster's contents, and the
        // table does not say how long it is.
        assert_eq!(image.read_cluster(Cursor::new(&bytes), 0), Ok(None));

        // The tree names the offset, and no end it would have had to invent.
        let tree = image.to_uast().expect("a tree");
        let text = format!("{tree:?}");
        assert!(text.contains("stream_offset"), "{text}");
    }

    #[test]
    fn an_image_whose_layout_is_unsupported_is_refused() {
        // Payloads in a second file: following the ordinary tables here would name
        // offsets in this file that hold metadata, not data.
        let mut external = empty_image(16, 3, 1);
        external[72..80].copy_from_slice(&(1u64 << 2).to_be_bytes());
        assert_eq!(
            Qcow2Image::read(Cursor::new(&external)),
            Err(DiskError::Unsupported {
                what: "an external data file"
            })
        );

        // Wider level-2 entries: the entries do not mean what this reader reads.
        let mut extended = empty_image(16, 3, 1);
        extended[72..80].copy_from_slice(&(1u64 << 4).to_be_bytes());
        assert_eq!(
            Qcow2Image::read(Cursor::new(&extended)),
            Err(DiskError::Unsupported {
                what: "extended L2 entries"
            })
        );
    }

    #[test]
    fn the_largest_cluster_can_be_read_back() {
        // Two megabytes is the largest cluster the format allows, and larger than a
        // metadata table may allocate — but a cluster is payload, not a table.
        const L1: usize = 0x3_0000;
        const L2: usize = 0x4_0000;
        const DATA: usize = 0x6_0000;

        let mut bytes = vec![0u8; DATA + (1 << 21)];
        bytes[0..4].copy_from_slice(&0x5146_49FBu32.to_be_bytes());
        bytes[4..8].copy_from_slice(&3u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&21u32.to_be_bytes());
        bytes[24..32].copy_from_slice(&(1u64 << 21).to_be_bytes());
        bytes[36..40].copy_from_slice(&1u32.to_be_bytes());
        bytes[40..48].copy_from_slice(&(L1 as u64).to_be_bytes());
        bytes[96..100].copy_from_slice(&4u32.to_be_bytes());
        bytes[100..104].copy_from_slice(&112u32.to_be_bytes());
        bytes[L1..L1 + 8].copy_from_slice(&(L2 as u64).to_be_bytes());
        bytes[L2..L2 + 8].copy_from_slice(&(DATA as u64).to_be_bytes());
        bytes[DATA + 7] = 0x5A;

        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");
        let cluster = image
            .read_cluster(Cursor::new(&bytes), 0)
            .expect("a read")
            .expect("a cluster in this file");
        assert_eq!(cluster.len(), 1 << 21);
        assert_eq!(cluster[7], 0x5A);
    }

    #[test]
    fn a_header_that_is_not_a_qcow2_header_is_refused() {
        let bytes = vec![0u8; 1024];

        assert_eq!(
            Qcow2Image::read(Cursor::new(&bytes)),
            Err(DiskError::BadMagic {
                expected: "qcow2",
                found: [0, 0, 0, 0]
            })
        );
    }

    #[test]
    fn the_image_becomes_a_tree_that_keeps_the_mapping() {
        let bytes = image();
        let image = Qcow2Image::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("the tree assembles") else {
            panic!("expected a spine tree");
        };

        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::QCOW2));
        let root = tree.body().expect("a root has one body");
        assert_eq!(tree.node(root).node_type, Qcow2Node::Image.node_type());

        // The header and one region.
        assert_eq!(tree.node(root).children.len(), 2);
        let header = tree.node(root).children[0];
        assert_eq!(tree.node(header).node_type, Qcow2Node::Header.node_type());
        assert_eq!(
            tree.node(header).attribute("virtual_bytes"),
            Some(&AttributeValue::Integer((CLUSTER_BYTES * 3) as i64))
        );
        assert_eq!(
            tree.node(header).attribute("compression"),
            Some(&AttributeValue::Text("zlib".to_string()))
        );

        // The region holds only the clusters that are not unwritten, and says how
        // many it left out.
        let region = tree.node(root).children[1];
        assert_eq!(tree.node(region).node_type, Qcow2Node::Region.node_type());
        assert_eq!(tree.node(region).children.len(), 2);
        assert_eq!(
            tree.node(region).attribute("unwritten"),
            Some(&AttributeValue::Integer(1))
        );

        // A cluster held in the file names its bytes; a zero cluster names none.
        let host = tree.node(region).children[0];
        assert_eq!(
            tree.node(host).attribute("state"),
            Some(&AttributeValue::Text("host".to_string()))
        );
        assert_eq!(
            tree.node(host).attribute("begin"),
            Some(&AttributeValue::Integer(0x5_0000))
        );
        let zero = tree.node(region).children[1];
        assert_eq!(
            tree.node(zero).attribute("state"),
            Some(&AttributeValue::Text("zero".to_string()))
        );
        assert_eq!(tree.node(zero).attribute("begin"), None);
    }

    /// A qcow2 image generated on this machine, read back through the mapping.
    #[test]
    #[ignore = "runs qemu-img, which this machine has"]
    fn a_generated_image_maps_its_clusters() {
        let path = std::env::temp_dir().join("uast-qcow2-probe.qcow2");
        let generated = std::process::Command::new("qemu-img")
            .args([
                "create",
                "-q",
                "-f",
                "qcow2",
                path.to_str().unwrap_or_default(),
                "8M",
            ])
            .status();
        if !generated.map(|status| status.success()).unwrap_or(false) {
            return;
        }

        let handle = std::fs::File::open(&path).expect("the image qemu-img wrote");
        let image = Qcow2Image::read(handle).expect("an image");

        // A fresh image maps a virtual disk and holds nothing yet.
        assert_eq!(image.header.version, 3);
        assert_eq!(image.header.cluster_bits, 16);
        assert_eq!(image.header.virtual_bytes, 8 * 1024 * 1024);
        assert_eq!(image.header.clusters(), 128);
        assert_eq!(image.present(), 0);
        assert!(!image.header.has_backing_file());

        // Every cluster of the virtual disk reads as zeros, because no backing file
        // supplies it.
        assert_eq!(
            image.cluster_at(0).map(|cluster| cluster.state),
            Some(Qcow2ClusterState::Zero)
        );
        assert!(image.to_uast().is_ok());

        std::fs::remove_file(&path).ok();
    }

    /// A compressed image generated on this machine, read back through the mapping.
    ///
    /// This is the test that pins the compressed entry's layout: qemu-img writes 128
    /// clusters of identical content, so each stream is 81 bytes long and the offsets
    /// run 81, 162, 243 … — unaligned, and with no size in the table at all.
    #[test]
    #[ignore = "runs qemu-img, which this machine has"]
    fn a_generated_compressed_image_names_its_streams() {
        let raw = std::env::temp_dir().join("uast-qcow2-compressed.raw");
        let path = std::env::temp_dir().join("uast-qcow2-compressed.qcow2");
        // Eight megabytes of one repeated pattern: every cluster compresses.
        let fill = b"abababababababababababababababab";
        let mut content = Vec::with_capacity(8 * 1024 * 1024);
        while content.len() < 8 * 1024 * 1024 {
            content.extend_from_slice(fill);
        }
        if std::fs::write(&raw, &content).is_err() {
            return;
        }
        let converted = std::process::Command::new("qemu-img")
            .args([
                "convert",
                "-f",
                "raw",
                "-O",
                "qcow2",
                "-c",
                raw.to_str().unwrap_or_default(),
                path.to_str().unwrap_or_default(),
            ])
            .status();
        if !converted.map(|status| status.success()).unwrap_or(false) {
            std::fs::remove_file(&raw).ok();
            return;
        }

        let handle = std::fs::File::open(&path).expect("the image qemu-img wrote");
        let image = Qcow2Image::read(handle).expect("an image");
        assert_eq!(image.header.compression.name(), "zlib");
        assert_eq!(image.present(), 128, "every cluster is stored, compressed");

        // The stream offsets are byte offsets, not cluster indices and not sectors:
        // they advance by the length of each stream and are not aligned.
        let offsets: Vec<u64> = (0..3)
            .filter_map(|cluster| {
                image
                    .cluster_at(cluster)
                    .and_then(|cluster| cluster.state.stream_offset())
            })
            .collect();
        assert_eq!(offsets.len(), 3, "the first clusters are compressed");
        assert!(offsets[0] > 0);
        assert!(
            offsets[1] > offsets[0] && offsets[2] > offsets[1],
            "offsets advance: {offsets:?}"
        );
        assert_eq!(
            offsets[1] - offsets[0],
            offsets[2] - offsets[1],
            "equal streams are equal lengths apart"
        );
        assert_ne!(offsets[1] % 512, 0, "the second stream is not aligned");

        // A compressed cluster is present and has no range: its bytes are the stream's,
        // and the table does not say how long the stream is.
        let cluster = image.cluster_at(0).expect("a cluster");
        assert!(cluster.state.is_present());
        assert_eq!(cluster.state.range(), None);

        std::fs::remove_file(&raw).ok();
        std::fs::remove_file(&path).ok();
    }
}
