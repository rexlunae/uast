use std::collections::BTreeSet;

/// The platforms a build's files declare: every operating system and
/// processor name they compare the platform being built for with (GN:
/// `target_os == "android"`, `current_cpu != "arm64"`). Each is a
/// configuration the build can be evaluated for, in the build system's own
/// spelling of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformNames {
    /// Operating systems (GN: `linux`, `win`, `mac`, `android`).
    pub os: BTreeSet<String>,
    /// Processors (GN: `x64`, `x86`, `arm`, `arm64`).
    pub cpu: BTreeSet<String>,
}

impl PlatformNames {
    /// Adds what `other` names.
    pub fn extend(&mut self, other: &PlatformNames) {
        self.os.extend(other.os.iter().cloned());
        self.cpu.extend(other.cpu.iter().cloned());
    }
}
