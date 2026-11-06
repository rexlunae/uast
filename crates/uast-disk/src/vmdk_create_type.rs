//! Which shape of the VMDK family a descriptor says the disk is.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The descriptor's `createType`: how the disk was laid out when it was created.
///
/// It is a claim about the extents — one sparse file, one flat file, a run of files of at
/// most 2 GB each, a compressed stream — and it decides how the rest of the descriptor is to
/// be read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VmdkCreateType {
    MonolithicSparse,
    MonolithicFlat,
    TwoGbMaxExtentSparse,
    TwoGbMaxExtentFlat,
    StreamOptimized,
    Vmfs,
    VmfsSparse,
    VmfsThin,
    VmfsRaw,
    VmfsRawDeviceMap,
    VmfsPassthroughRawDeviceMap,
    FullDevice,
    PartitionedDevice,
    SeSparse,
    Custom,
    /// A type this repository has no name for, kept as the descriptor wrote it.
    Other(String),
}

impl VmdkCreateType {
    /// The type a descriptor names.
    pub fn of_name(name: &str) -> Self {
        match name {
            "monolithicSparse" => Self::MonolithicSparse,
            "monolithicFlat" => Self::MonolithicFlat,
            "twoGbMaxExtentSparse" => Self::TwoGbMaxExtentSparse,
            "twoGbMaxExtentFlat" => Self::TwoGbMaxExtentFlat,
            "streamOptimized" => Self::StreamOptimized,
            "vmfs" => Self::Vmfs,
            "vmfsSparse" => Self::VmfsSparse,
            "vmfsThin" => Self::VmfsThin,
            "vmfsRaw" => Self::VmfsRaw,
            "vmfsRawDeviceMap" => Self::VmfsRawDeviceMap,
            "vmfsPassthroughRawDeviceMap" => Self::VmfsPassthroughRawDeviceMap,
            "fullDevice" => Self::FullDevice,
            "partitionedDevice" => Self::PartitionedDevice,
            "seSparse" => Self::SeSparse,
            "custom" => Self::Custom,
            other => Self::Other(other.to_string()),
        }
    }

    /// The name the descriptor writes for this type.
    pub fn name(&self) -> &str {
        match self {
            Self::MonolithicSparse => "monolithicSparse",
            Self::MonolithicFlat => "monolithicFlat",
            Self::TwoGbMaxExtentSparse => "twoGbMaxExtentSparse",
            Self::TwoGbMaxExtentFlat => "twoGbMaxExtentFlat",
            Self::StreamOptimized => "streamOptimized",
            Self::Vmfs => "vmfs",
            Self::VmfsSparse => "vmfsSparse",
            Self::VmfsThin => "vmfsThin",
            Self::VmfsRaw => "vmfsRaw",
            Self::VmfsRawDeviceMap => "vmfsRawDeviceMap",
            Self::VmfsPassthroughRawDeviceMap => "vmfsPassthroughRawDeviceMap",
            Self::FullDevice => "fullDevice",
            Self::PartitionedDevice => "partitionedDevice",
            Self::SeSparse => "seSparse",
            Self::Custom => "custom",
            Self::Other(name) => name,
        }
    }
}

impl fmt::Display for VmdkCreateType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkCreateType;

    #[test]
    fn the_types_round_trip_through_their_names() {
        for name in [
            "monolithicSparse",
            "monolithicFlat",
            "twoGbMaxExtentSparse",
            "twoGbMaxExtentFlat",
            "streamOptimized",
            "vmfs",
            "vmfsSparse",
            "vmfsThin",
            "vmfsRaw",
            "vmfsRawDeviceMap",
            "vmfsPassthroughRawDeviceMap",
            "fullDevice",
            "partitionedDevice",
            "seSparse",
            "custom",
            "somethingNew",
        ] {
            assert_eq!(VmdkCreateType::of_name(name).name(), name);
        }
        assert_eq!(
            VmdkCreateType::of_name("monolithicSparse"),
            VmdkCreateType::MonolithicSparse
        );
    }
}
