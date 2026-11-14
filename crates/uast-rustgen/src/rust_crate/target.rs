use super::{TargetArch, TargetOs};

/// A platform a crate is built for, as Rust's `cfg` names it: its
/// `target_os` and `target_arch`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Target {
    pub os: TargetOs,
    pub arch: TargetArch,
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.os, self.arch)
    }
}
