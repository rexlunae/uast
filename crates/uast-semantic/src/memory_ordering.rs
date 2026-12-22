use serde::{Deserialize, Serialize};

/// Memory synchronization ordering for atomic operations and fences
/// (C11/C++11 `std::memory_order`, Rust `std::sync::atomic::Ordering`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemoryOrdering {
    Relaxed,
    Acquire,
    Release,
    AcqRel,
    #[default]
    SeqCst,
}
