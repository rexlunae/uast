use serde::{Deserialize, Serialize};

/// Memory layout rule for a [`TypeDefinition::Record`](crate::TypeDefinition::Record).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecordLayout {
    /// Standard C `#[repr(C)]` field alignment and tail padding.
    #[default]
    C,
    /// Packed layout with alignment capped at `align` bytes (`#[repr(C, packed(N))]`, `1` for unaligned).
    Packed(u64),
    /// Minimum alignment raised to `align` bytes (`#[repr(C, align(N))]`, C++ `alignas(N)`).
    Aligned(u64),
    /// Same ABI representation as its single non-zero-sized field (`#[repr(transparent)]`).
    Transparent,
}
