use crate::ensure;
use crate::failure::Result;

/// A value of Rust's `cfg(target_os)`, such as `linux`, `macos` or
/// `windows`; a build system's own spelling (GN's `mac`, `win`) is not one
/// and is refused, so it cannot reach a `cfg` unchanged.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct TargetOs(String);

/// The values `target_os` takes on Rust's targets.
const KNOWN: &[&str] = &[
    "aix",
    "android",
    "cuda",
    "dragonfly",
    "emscripten",
    "espidf",
    "freebsd",
    "fuchsia",
    "haiku",
    "hermit",
    "horizon",
    "hurd",
    "illumos",
    "ios",
    "l4re",
    "linux",
    "macos",
    "netbsd",
    "none",
    "nto",
    "nuttx",
    "openbsd",
    "psp",
    "redox",
    "rtems",
    "solaris",
    "solid_asp3",
    "teeos",
    "trusty",
    "tvos",
    "uefi",
    "unknown",
    "visionos",
    "vita",
    "vxworks",
    "wasi",
    "watchos",
    "windows",
    "xous",
    "zkvm",
];

impl TargetOs {
    /// `name`, which must be a value Rust's `target_os` takes.
    pub fn new(name: &str) -> Result<Self> {
        ensure!(
            KNOWN.contains(&name),
            "`{name}` is not a value of Rust's target_os"
        );
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for TargetOs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for TargetOs {
    type Error = crate::Error;

    fn try_from(name: String) -> Result<Self> {
        Self::new(&name)
    }
}

impl From<TargetOs> for String {
    fn from(value: TargetOs) -> String {
        value.0
    }
}
