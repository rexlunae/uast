//! How one VMDK extent stores its part of the disk.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The kind an extent line names: the third word of the line.
///
/// The kind decides what the extent's file is. A **flat** extent is plain disk bytes at an
/// offset; a **sparse** one is a file with a header and grain tables; a **zero** extent has no
/// file at all and reads as zeros. The VMFS kinds are the same ideas on an ESX datastore.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VmdkExtentKind {
    Flat,
    Sparse,
    Zero,
    Vmfs,
    VmfsSparse,
    VmfsRdm,
    VmfsRaw,
    SeSparse,
    /// A kind this repository has no name for, kept as the descriptor wrote it.
    Other(String),
}

impl VmdkExtentKind {
    /// The kind a descriptor word names.
    pub fn of_name(name: &str) -> Self {
        match name {
            "FLAT" => Self::Flat,
            "SPARSE" => Self::Sparse,
            "ZERO" => Self::Zero,
            "VMFS" => Self::Vmfs,
            "VMFSSPARSE" => Self::VmfsSparse,
            "VMFSRDM" => Self::VmfsRdm,
            "VMFSRAW" => Self::VmfsRaw,
            "SESPARSE" => Self::SeSparse,
            other => Self::Other(other.to_string()),
        }
    }

    /// The word the descriptor writes for this kind.
    pub fn name(&self) -> &str {
        match self {
            Self::Flat => "FLAT",
            Self::Sparse => "SPARSE",
            Self::Zero => "ZERO",
            Self::Vmfs => "VMFS",
            Self::VmfsSparse => "VMFSSPARSE",
            Self::VmfsRdm => "VMFSRDM",
            Self::VmfsRaw => "VMFSRAW",
            Self::SeSparse => "SESPARSE",
            Self::Other(name) => name,
        }
    }

    /// Whether the extent has a file behind it at all.
    pub fn has_file(&self) -> bool {
        !matches!(self, Self::Zero)
    }

    /// Whether the extent's file names an offset into itself, as a flat extent's does.
    pub fn has_offset(&self) -> bool {
        matches!(
            self,
            Self::Flat | Self::Vmfs | Self::VmfsRdm | Self::VmfsRaw
        )
    }
}

impl fmt::Display for VmdkExtentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkExtentKind;

    #[test]
    fn the_kinds_round_trip_and_an_unknown_one_is_kept() {
        for name in [
            "FLAT",
            "SPARSE",
            "ZERO",
            "VMFS",
            "VMFSSPARSE",
            "VMFSRDM",
            "VMFSRAW",
            "SESPARSE",
            "FUTURE",
        ] {
            assert_eq!(VmdkExtentKind::of_name(name).name(), name);
        }
        assert_eq!(
            VmdkExtentKind::of_name("FUTURE"),
            VmdkExtentKind::Other("FUTURE".to_string())
        );
        assert!(!VmdkExtentKind::Zero.has_file());
        assert!(VmdkExtentKind::Flat.has_offset());
        assert!(!VmdkExtentKind::Sparse.has_offset());
    }
}
