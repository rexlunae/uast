use serde::{Deserialize, Serialize};
use uast_core::ByteOrder;

/// Target ABI layout parameters used by [`Program::layout`](crate::Program::layout).
/// Defaults to LP64 little-endian (8-byte pointers, 8-byte pointer alignment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TargetLayout {
    pub pointer_bytes: u8,
    pub pointer_align: u8,
    pub endianness: ByteOrder,
    pub max_align: u8,
}

impl Default for TargetLayout {
    fn default() -> Self {
        Self::lp64()
    }
}

impl TargetLayout {
    /// 64-bit LP64 little-endian (Linux/macOS x86_64 and AArch64).
    pub const fn lp64() -> Self {
        Self {
            pointer_bytes: 8,
            pointer_align: 8,
            endianness: ByteOrder::Little,
            max_align: 16,
        }
    }

    /// 32-bit ILP32 little-endian (x86, ARM32, wasm32).
    pub const fn ilp32() -> Self {
        Self {
            pointer_bytes: 4,
            pointer_align: 4,
            endianness: ByteOrder::Little,
            max_align: 8,
        }
    }

    /// 64-bit big-endian.
    pub const fn lp64_big_endian() -> Self {
        Self {
            pointer_bytes: 8,
            pointer_align: 8,
            endianness: ByteOrder::Big,
            max_align: 16,
        }
    }
}
