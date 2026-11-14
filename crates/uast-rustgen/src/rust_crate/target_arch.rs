use crate::ensure;
use crate::failure::Result;

/// A value of Rust's `cfg(target_arch)`, such as `x86_64` or `aarch64`; a
/// build system's own spelling (GN's `x64`, `arm64`) is not one and is
/// refused, so it cannot reach a `cfg` unchanged.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct TargetArch(String);

/// The values `target_arch` takes on Rust's targets.
const KNOWN: &[&str] = &[
    "aarch64",
    "amdgpu",
    "arm",
    "arm64ec",
    "avr",
    "bpf",
    "csky",
    "hexagon",
    "loongarch32",
    "loongarch64",
    "m68k",
    "mips",
    "mips32r6",
    "mips64",
    "mips64r6",
    "msp430",
    "nvptx64",
    "powerpc",
    "powerpc64",
    "riscv32",
    "riscv64",
    "s390x",
    "sparc",
    "sparc64",
    "wasm32",
    "wasm64",
    "x86",
    "x86_64",
    "xtensa",
];

impl TargetArch {
    /// `name`, which must be a value Rust's `target_arch` takes.
    pub fn new(name: &str) -> Result<Self> {
        ensure!(
            KNOWN.contains(&name),
            "`{name}` is not a value of Rust's target_arch"
        );
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for TargetArch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for TargetArch {
    type Error = crate::Error;

    fn try_from(name: String) -> Result<Self> {
        Self::new(&name)
    }
}

impl From<TargetArch> for String {
    fn from(value: TargetArch) -> String {
        value.0
    }
}
