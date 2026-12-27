use serde::{Deserialize, Serialize};

/// ABI calling convention of a function, function type, or external declaration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CallingConvention {
    /// Language/target default calling convention.
    #[default]
    Default,
    /// Platform C ABI (`extern "C"`).
    C,
    /// C++ ABI (mangled symbol, as for a C++-linkage function).
    Cxx,
    /// Platform system ABI (`extern "system"`, `stdcall` on Win32 / C elsewhere).
    System,
    /// x86 `stdcall`.
    Stdcall,
    /// x86 `fastcall`.
    Fastcall,
    /// Rust ABI (`extern "Rust"`).
    Rust,
    /// Swift ABI (`extern "Swift"`).
    Swift,
}
