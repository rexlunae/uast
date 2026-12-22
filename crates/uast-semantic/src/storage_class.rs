use serde::{Deserialize, Serialize};

/// Storage duration / thread affinity of a [`Global`](crate::Global).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StorageClass {
    /// One shared instance for the entire process (`static`).
    #[default]
    Static,
    /// One independent instance per OS/runtime thread (`thread_local!`, C++ `thread_local`).
    ThreadLocal,
}
