//! The header of a qcow2 image.

use serde::{Deserialize, Serialize};

use crate::DiskError;

/// What a qcow2 header declares.
///
/// Every field is **big-endian**, which is the first thing the format disagrees
/// with the other containers in this crate about: GGUF, safetensors, the GUID
/// table and the half of ISO 9660 that is little-endian all read the other way, so
/// a reader that reuses those helpers silently reads `3` as `0x03000000`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Qcow2Header {
    /// The format version, which is 2 or 3.
    pub version: u32,
    /// The log of the cluster size, which is 16 for the usual 64 KiB.
    pub cluster_bits: u32,
    /// How large the virtual disk is, in bytes.
    pub virtual_bytes: u64,
    /// The name of the image this one was built from, when it was.
    pub backing_file: Option<String>,
    /// How many entries the level-1 table has.
    pub l1_entries: u32,
    /// The file offset of the level-1 table.
    pub l1_offset: u64,
    /// The file offset of the reference-count table.
    pub refcount_offset: u64,
    /// How many clusters the reference-count table occupies.
    pub refcount_clusters: u32,
    /// How many snapshots the image holds.
    pub snapshots: u32,
    /// The file offset of the snapshot table, when it has one.
    pub snapshots_offset: u64,
    /// The features a reader must understand to read the image.
    pub incompatible_features: u64,
    /// The features a reader may ignore.
    pub compatible_features: u64,
    /// The features a write would clear.
    pub autoclear_features: u64,
    /// How the compressed clusters are compressed.
    pub compression: Qcow2Compression,
}

impl Qcow2Header {
    /// The signature a qcow2 file opens with.
    pub const MAGIC: u32 = 0x5146_49FB;

    /// The size of one cluster, in bytes.
    pub fn cluster_bytes(&self) -> u64 {
        1u64 << self.cluster_bits
    }

    /// How many clusters the virtual disk is made of.
    pub fn clusters(&self) -> u64 {
        self.virtual_bytes.div_ceil(self.cluster_bytes())
    }

    /// Whether the image has a backing file.
    pub fn has_backing_file(&self) -> bool {
        self.backing_file.is_some()
    }
}

/// How the compressed clusters of an image are compressed.
///
/// The format started with one algorithm and added a second, so the set is a
/// closed set with a version behind it rather than an open name: the bit in
/// `incompatible_features` says which, and an image that sets neither uses the
/// original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Qcow2Compression {
    /// The original: a zlib stream per cluster.
    Zlib,
    /// A zstd stream per cluster, which a reader must refuse to guess at.
    Zstd,
}

impl Qcow2Compression {
    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Zlib => "zlib",
            Self::Zstd => "zstd",
        }
    }

    /// The algorithm the header's feature bits name.
    pub const fn of_features(incompatible: u64) -> Self {
        if incompatible & (1 << 3) == 0 {
            Self::Zlib
        } else {
            Self::Zstd
        }
    }
}

/// The header as the file writes it, which is big-endian throughout.
///
/// The backing file's name is not in the header block: the header says where it is
/// and how long, so the reader fetches it here rather than leaving a caller to
/// stitch two reads together.
pub(crate) fn header_of<R: std::io::Read + std::io::Seek>(
    source: &mut crate::disk_source::Source<R>,
) -> Result<Qcow2Header, DiskError> {
    let bytes = source.bytes_at(0, 104, "qcow2 header")?;
    let u32_be = |offset: usize| u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
    let u64_be = |offset: usize| u64::from_be_bytes(bytes[offset..offset + 8].try_into().unwrap());

    let magic = u32_be(0);
    if magic != Qcow2Header::MAGIC {
        return Err(DiskError::BadMagic {
            expected: "qcow2",
            found: [bytes[3], bytes[2], bytes[1], bytes[0]],
        });
    }

    let version = u32_be(4);
    if !(2..=3).contains(&version) {
        return Err(DiskError::Unknown {
            what: "qcow2 version",
            value: u64::from(version),
        });
    }

    let cluster_bits = u32_be(20);
    if !(9..=21).contains(&cluster_bits) {
        return Err(DiskError::Unknown {
            what: "cluster size log",
            value: u64::from(cluster_bits),
        });
    }

    // The name of the image this one was built from, when it names one.
    let backing_at = u64_be(8);
    let backing_bytes = u32_be(16);
    let backing_file = if backing_at == 0 || backing_bytes == 0 {
        None
    } else {
        let name = source.bytes_at(backing_at, u64::from(backing_bytes), "backing file name")?;
        Some(String::from_utf8_lossy(&name).to_string())
    };

    let incompatible_features = if version >= 3 { u64_be(72) } else { 0 };

    Ok(Qcow2Header {
        version,
        cluster_bits,
        virtual_bytes: u64_be(24),
        backing_file,
        l1_entries: u32_be(36),
        l1_offset: u64_be(40),
        refcount_offset: u64_be(48),
        refcount_clusters: u32_be(56),
        snapshots: u32_be(60),
        snapshots_offset: u64_be(64),
        incompatible_features,
        compatible_features: if version >= 3 { u64_be(80) } else { 0 },
        autoclear_features: if version >= 3 { u64_be(88) } else { 0 },
        compression: Qcow2Compression::of_features(incompatible_features),
    })
}
