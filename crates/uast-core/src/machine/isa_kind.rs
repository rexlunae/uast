use serde::{Deserialize, Serialize};
use std::fmt;

/// What kind of processor an instruction set is executed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IsaKind {
    /// A general-purpose processor or microcontroller.
    Cpu,
    /// A digital signal processor: a CPU whose instruction set is built around
    /// multiply-accumulate and parallel issue (TMS320, SHARC, Hexagon).
    Dsp,
    /// A graphics or compute processor's own machine instruction set (NVIDIA SASS,
    /// AMD GCN/RDNA, Intel Xe, Arm Mali).
    Gpu,
    /// An instruction set no hardware executes directly, which is translated or
    /// interpreted first: PTX, SPIR-V, DXIL, WebAssembly, eBPF.
    Virtual,
}

impl IsaKind {
    /// The spelling used in attributes: `cpu`, `dsp`, `gpu` or `virtual`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Dsp => "dsp",
            Self::Gpu => "gpu",
            Self::Virtual => "virtual",
        }
    }
}

impl fmt::Display for IsaKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
